import datetime
import sys
from pathlib import Path

import numpy as np
import pandas as pd

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
ORDERS = {"le": "<", "be": ">"}


def numbers():
    return pd.DataFrame(
        {
            "b": pd.array([1, -100, 100, None, 0], dtype="Int8"),
            "i": pd.array([30000, -32767, None, 7, 0], dtype="Int16"),
            "l": pd.array([2000000000, -2147483647, 5, None, 0], dtype="Int32"),
            "f": pd.array([0.1, -2.5, None, 1e30, 3.0], dtype="float32"),
            "d": pd.array([0.1, -2.5, None, 1e300, 3.0], dtype="float64"),
            "s": ["a", "", "hello world", "x", "naïve"],
        }
    )


def dates():
    return pd.DataFrame(
        {
            "day": pd.to_datetime(["1960-01-01", "1970-01-01", "2024-02-29", None, "1900-01-01"]),
            "moment": pd.to_datetime(
                ["1960-01-01 00:00:00", "1970-01-01 00:00:01", "2024-02-29 13:45:30.123", None, "2000-12-31 23:59:59"], format="ISO8601"
            ),
        }
    )


def labelled():
    frame = pd.DataFrame(
        {
            "sex": pd.Categorical(["male", "female", "male", None, "female"], categories=["male", "female"]),
            "grade": pd.Categorical(["low", "high", "mid", "low", None], categories=["low", "mid", "high"]),
            "score": [1.5, 2.5, 3.5, 4.5, 5.5],
        }
    )
    return frame


def long_text():
    return pd.DataFrame({"note": ["short", "x" * 3000, "", "line one\nline two", "end"], "n": [1, 2, 3, 4, 5]})


def arabic():
    return pd.DataFrame({"name": ["أحمد", "فاطمة", "", "عمر", "ليلى"], "n": [1, 2, 3, 4, 5]})


def write(frame, name, version, order, **options):
    path = OUT / f"{name}_{version}_{ORDERS_NAME[order]}.dta"
    frame.to_stata(path, version=version, byteorder=order, write_index=False, **options)
    return path


ORDERS_NAME = {"<": "le", ">": "be"}


def text(value, single=False):
    if pd.isna(value):
        return ""
    if isinstance(value, (pd.Timestamp, datetime.datetime)):
        stamp = value.strftime("%Y-%m-%dT%H:%M:%S")
        millis = value.microsecond // 1000
        return f"{stamp}.{millis:03d}" if millis else stamp
    if isinstance(value, (float, np.floating)):
        shortest = str(np.float32(value)) if single else repr(float(value))
        return shortest.replace("e+", "e")
    if isinstance(value, str):
        return '"' + value.replace('"', '""') + '"' if any(c in value for c in ',"\n') else value
    return str(int(value))


def expected(frame, name, dates=()):
    columns = []
    for column in frame.columns:
        single = str(frame[column].dtype) == "float32"
        cells = [text(value, single) for value in frame[column].tolist()]
        if column == (dates[0] if dates else None):
            cells = [cell.split("T")[0] for cell in cells]
        columns.append(cells)
    lines = [",".join(frame.columns)] + [",".join(row) for row in zip(*columns)]
    (OUT / f"{name}.expected.csv").write_text("\n".join(lines) + "\n", encoding="utf-8")


def codes(frame):
    result = frame.copy()
    for column in result.columns:
        if isinstance(result[column].dtype, pd.CategoricalDtype):
            result[column] = pd.array(result[column].cat.codes.replace(-1, pd.NA), dtype="Int8")
    return result


expected(numbers(), "numbers")
expected(dates(), "dates", dates=("day", "moment"))
expected(codes(labelled()), "labelled")
expected(long_text(), "strl")
expected(arabic(), "arabic")
expected(numbers().iloc[:0], "empty")

for version in (114, 117, 118, 119):
    for order in ("<", ">"):
        write(numbers(), "numbers", version, order, variable_labels={"b": "A byte", "d": "A double"}, data_label="numbers")
        write(dates(), "dates", version, order, convert_dates={"day": "td", "moment": "tc"})
        write(labelled(), "labelled", version, order, variable_labels={"sex": "Sex of person"})
    if version >= 117:
        write(long_text(), "strl", version, "<", convert_strl=["note"])
        write(long_text(), "strl", version, ">", convert_strl=["note"])
    if version >= 118:
        write(arabic(), "arabic", version, "<")
write(numbers().iloc[:0], "empty", 118, "<")
