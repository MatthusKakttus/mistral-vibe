"""The usage bar's track darkens across the part of the month already gone."""

from __future__ import annotations

from e2e.app_server.config import COLUMNS, ROWS
from e2e.app_server.scenario import Timeline, take_snapshot

handshake = {
    "account/read": {
        "account": {
            "status": "ready",
            "plan": {"kind": "chat", "name": "TEAM", "title": "Team"},
            "planOffer": None,
            "rateLimitAction": None,
            "budget": {
                "usagePercentage": 40.0,
                "paygEnabled": False,
                # The replay clock stands at 2026-09-10T09:00:45Z, 21 of the month's 31 days
                # after its 2026-08-20 start: 4 of the bar's 6 cells have lapsed.
                "resetAt": "2026-09-20T00:00:00Z",
            },
        }
    }
}

_LEFT = "← sessions · /test/workdir"
_RIGHT = "usage ██▍    40% · ctx        0/600k"
screen_rows = {ROWS - 1: _LEFT.ljust(COLUMNS - len(_RIGHT)) + _RIGHT}
screen_contains = ("usage ██▍    40% · ctx",)

timeline: Timeline = [take_snapshot()]
