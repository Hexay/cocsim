export const POLICY = "policy";
/** The only Town Hall a trained policy plays. */
export const POLICY_HALL = 9;

export const MINDS: Record<string, { name: string; text: string }> = {
  person: { name: "You", text: "You place every troop yourself." },
  auto: { name: "Automatic attacker", text: "The computer attacks and you watch." },
  policy: { name: "Trained policy", text: `Learned by practice. Town Hall ${POLICY_HALL} only, with its own army.` },
  recorded: { name: "Recorded attacker", text: "" },
};
export const mindName = (mind: string) => MINDS[mind]?.name ?? mind;
