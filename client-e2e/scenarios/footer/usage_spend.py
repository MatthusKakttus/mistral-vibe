"""The usage gauge leads with what the plan spent of its budget, estimated from the share used."""

from __future__ import annotations

from e2e.app_server.config import COLUMNS, ROWS
from e2e.app_server.scenario import Timeline

handshake = {
    "account/read": {
        "account": {
            "status": "ready",
            "plan": {"kind": "chat", "name": "INDIVIDUAL", "title": "Pro"},
            "planOffer": None,
            "rateLimitAction": None,
            "budget": {
                "usagePercentage": 27.3738616,
                "initialBudget": 127.5,
                "paygEnabled": False,
            },
        }
    }
}

_LEFT = "← sessions · /test/workdir"
# 27.3738616% of €127.50 spent, before the bar the amount leads.
_RIGHT = "€34.9/€127.5 · usage █▋     27% · ctx        0/600k"
screen_rows = {ROWS - 1: _LEFT.ljust(COLUMNS - len(_RIGHT)) + _RIGHT}
screen_contains = ("€34.9/€127.5 · usage ",)

timeline: Timeline = []
