"""The policy network: a transformer over the view's tokens, a choice of kind, then a pointer to one of its targets."""
from collections import namedtuple

import numpy as np
import torch
from torch import nn

from cocsim.rl.army import KINDS
from cocsim.rl.features import COLUMNS, GLOBALS, TOKENS, targets

Choice = namedtuple("Choice", "action logp value")
NEVER = -1e9
TARGETS = torch.zeros(len(KINDS), TOKENS, dtype=torch.bool)
for _kind in range(len(KINDS)):
    if targets(_kind):
        TARGETS[_kind, targets(_kind)] = True
PLACED = TARGETS.any(1)


def batch(views, device="cpu"):
    """Tensors of several views, without the token slots none of them uses; "at" are the slots kept."""
    out = {k: torch.from_numpy(np.stack([v[k] for v in views])).to(device) for k in views[0]}
    out["at"] = out["mask"].any(0).nonzero()[:, 0]
    for k in ("tokens", "types", "mask"):
        out[k] = out[k][:, out["at"]]
    return out


class Network(nn.Module):
    def __init__(self, vocabulary, width=96, layers=3, heads=4):
        super().__init__()
        self.sizes = {"vocabulary": vocabulary, "width": width, "layers": layers, "heads": heads}
        self.register_buffer("targets", TARGETS, persistent=False)
        self.sort = nn.Embedding(vocabulary + 1, width)
        self.token = nn.Linear(COLUMNS, width)
        self.overall = nn.Sequential(nn.Linear(GLOBALS, width), nn.GELU(), nn.Linear(width, width))
        layer = nn.TransformerEncoderLayer(width, heads, 2 * width, dropout=0.0, activation="gelu", batch_first=True,
                                           norm_first=True)
        self.body = nn.TransformerEncoder(layer, layers, nn.LayerNorm(width), enable_nested_tensor=False)
        self.kind = nn.Linear(width, len(KINDS))
        self.query = nn.Linear(width, len(KINDS) * width)
        self.value = nn.Sequential(nn.Linear(width, width), nn.GELU(), nn.Linear(width, 1))
        for last in (self.kind, self.value[-1]):
            nn.init.orthogonal_(last.weight, 0.01)
            nn.init.zeros_(last.bias)

    def forward(self, b):
        """Log-probabilities of the kinds [B, K] and, for each kind, of its targets [B, K, kept slots], and the value."""
        whole = self.overall(b["overall"])[:, None]
        x = torch.cat([whole, self.token(b["tokens"]) + self.sort(b["types"])], 1)
        off = torch.cat([torch.zeros_like(b["mask"][:, :1]), ~b["mask"]], 1)
        x = self.body(x, src_key_padding_mask=off)
        head, tokens = x[:, 0], x[:, 1:]
        kinds = self.kind(head).masked_fill(~b["kinds"], NEVER).log_softmax(-1)
        scores = self.query(head).view(len(head), len(KINDS), -1) @ tokens.transpose(1, 2) / tokens.shape[-1] ** 0.5
        allowed = b["mask"][:, None] & self.targets[None, :, b["at"]]
        return kinds, scores.masked_fill(~allowed, NEVER).log_softmax(-1), self.value(head)[:, 0]


def logp_entropy(kinds, wheres, kind, slot):
    """Of the actions (`kind`, kept slot `slot`): their log-probability, and the entropies of kind and place."""
    rows = torch.arange(len(kind), device=kind.device)
    placed = PLACED.to(kind.device)[kind].float()
    logp = kinds[rows, kind] + placed * wheres[rows, kind, slot]
    of_kind = -(kinds.exp() * kinds.clamp(min=-100)).sum(-1)
    where = wheres[rows, kind]
    return logp, of_kind, placed * -(where.exp() * where.clamp(min=-100)).sum(-1)


class PolicyAttacker:
    """The network as an attacker (baselines.py). `greedy`: the most likely action instead of a draw."""

    def __init__(self, network, greedy=False):
        self.network, self.greedy = network, greedy
        self.device = next(network.parameters()).device

    @classmethod
    def load(cls, path, greedy=False):
        saved = torch.load(path, map_location="cpu", weights_only=True)
        network = Network(**saved["sizes"])
        network.load_state_dict(saved["weights"])
        return cls(network.eval(), greedy)

    def _pick(self, logits):
        return logits.argmax(-1) if self.greedy else torch.distributions.Categorical(logits=logits).sample()

    @torch.no_grad()
    def choose(self, views):
        b = batch(views, self.device)
        kinds, wheres, value = self.network(b)
        kind = self._pick(kinds)
        slot = self._pick(wheres[torch.arange(len(kind), device=self.device), kind])
        logp = logp_entropy(kinds, wheres, kind, slot)[0]
        tokens = torch.where(PLACED.to(self.device)[kind], b["at"][slot], 0)
        return [Choice(*c) for c in zip(zip(kind.tolist(), tokens.tolist()), logp.tolist(), value.tolist())]

    @torch.no_grad()
    def explain(self, view):
        """{"kinds": [probability], "wheres": [[token, probability]] per kind, "value"}: what the policy would do."""
        b = batch([view], self.device)
        kinds, wheres, value = self.network(b)
        at = b["at"].tolist()
        places = [[[t, p] for t, p in zip(at, wheres[0, k].exp().tolist()) if p > 1e-4] if PLACED[k] and view["kinds"][k]
                  else [] for k in range(len(KINDS))]
        return {"kinds": kinds[0].exp().tolist(), "wheres": places, "value": value.item()}


def save(network, path, **more):
    weights = {k: v.cpu() for k, v in network.state_dict().items()}
    torch.save({"sizes": network.sizes, "weights": weights, **more}, path)
