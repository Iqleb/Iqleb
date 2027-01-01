#!/usr/bin/env python3
import datetime
import os
import tempfile
import zoneinfo

import pyorc

OUT = os.path.abspath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "core", "tests", "fixtures", "orc-writer-zone", "ids")
)
SOURCE = "/usr/share/zoneinfo"
SHORT_IDS = {
    "ACT": "Australia/Darwin",
    "AET": "Australia/Sydney",
    "AGT": "America/Argentina/Buenos_Aires",
    "ART": "Africa/Cairo",
    "AST": "America/Anchorage",
    "BET": "America/Sao_Paulo",
    "BST": "Asia/Dhaka",
    "CAT": "Africa/Harare",
    "CNT": "America/St_Johns",
    "CST": "America/Chicago",
    "CTT": "Asia/Shanghai",
    "EAT": "Africa/Addis_Ababa",
    "ECT": "Europe/Paris",
    "IET": "America/Indiana/Indianapolis",
    "IST": "Asia/Kolkata",
    "JST": "Asia/Tokyo",
    "MIT": "Pacific/Apia",
    "NET": "Asia/Yerevan",
    "NST": "Pacific/Auckland",
    "PLT": "Asia/Karachi",
    "PNT": "America/Phoenix",
    "PRT": "America/Puerto_Rico",
    "PST": "America/Los_Angeles",
    "SST": "Pacific/Guadalcanal",
    "VST": "Asia/Ho_Chi_Minh",
}
WALL_TIMES = [
    datetime.datetime(1950, 7, 1, 12, 34, 56),
    datetime.datetime(1985, 7, 1, 12, 34, 56),
    datetime.datetime(2020, 1, 15, 12, 34, 56),
]

os.makedirs(OUT, exist_ok=True)
with tempfile.TemporaryDirectory() as database:
    for entry in os.listdir(SOURCE):
        os.symlink(os.path.join(SOURCE, entry), os.path.join(database, entry))
    for short, iana in SHORT_IDS.items():
        os.symlink(os.path.join(SOURCE, iana), os.path.join(database, short))
    os.environ["TZDIR"] = database
    zoneinfo.reset_tzpath([database])
    for short in SHORT_IDS:
        path = os.path.join(OUT, short + ".orc")
        with open(path, "wb") as handle:
            writer = pyorc.Writer(handle, "struct<ts:timestamp>", timezone=zoneinfo.ZoneInfo(short))
            for wall in WALL_TIMES:
                writer.write((wall,))
            writer.close()
        print(path, os.path.getsize(path))
