"""Errors shared by whole battles and sessions."""


class Unsupported(RuntimeError):
    """The battle needs something cocsim cannot play exactly."""
