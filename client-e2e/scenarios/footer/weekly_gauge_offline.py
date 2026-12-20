"""A DeepRelay key alone paints no weekly gauge: replay never asks the billing API."""

from __future__ import annotations

from e2e.app_server.config import COLUMNS, ROWS
from e2e.app_server.scenario import Timeline

handshake = {
    "account/read": {
        "account": {
            "status": "ready",
            "plan": {"kind": "chat", "name": "TEAM", "title": "Team"},
            "planOffer": None,
            "rateLimitAction": None,
            "budget": {"usagePercentage": 40.0, "paygEnabled": False},
        }
    }
}
env = {"DEEPRELAY_API_KEY": "pinned-key"}

_LEFT = "← sessions · /test/workdir"
_RIGHT = "usage ██▍    40% · ctx        0/600k"
screen_rows = {ROWS - 1: _LEFT.ljust(COLUMNS - len(_RIGHT)) + _RIGHT}
screen_excludes = ("weekly",)

timeline: Timeline = []
