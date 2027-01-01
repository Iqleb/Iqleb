import glob
import itertools
import os
import shutil
import sys

from pyspark.sql import SparkSession
from pyspark.sql.types import (
    ArrayType,
    DoubleType,
    IntegerType,
    LongType,
    MapType,
    StringType,
    StructField,
    StructType,
)

out = os.path.join(sys.argv[1], "spark")
os.makedirs(out, exist_ok=True)
spark = (
    SparkSession.builder.master("local[1]")
    .config("spark.ui.enabled", "false")
    .config("spark.sql.shuffle.partitions", "1")
    .getOrCreate()
)
schema = StructType([
    StructField("id", LongType(), False),
    StructField("name", StringType(), True),
    StructField("score", DoubleType(), False),
    StructField("tags", ArrayType(StringType(), True), True),
    StructField("attrs", MapType(StringType(), LongType(), True), True),
    StructField("inner", StructType([StructField("a", IntegerType(), True), StructField("b", StringType(), False)]), True),
    StructField("nested", ArrayType(ArrayType(IntegerType(), True), True), True),
])
rows = [
    (
        i,
        None if i % 3 == 0 else f"n{i % 7}",
        i / 3.0,
        None if i % 4 == 0 else ["a", None, str(i % 5)],
        None if i % 5 == 0 else {"k": i, "j": None},
        None if i % 6 == 0 else (None if i % 2 else i, str(i % 11)),
        None if i % 7 == 0 else [[1, None], [], [i]],
    )
    for i in range(2000)
]
df = spark.createDataFrame(rows, schema).coalesce(1)
required = df.select("id", "score")
for legacy, codec, writer, dictionary in itertools.product(
    ["true", "false"], ["none", "snappy", "gzip", "zstd"], ["PARQUET_1_0", "PARQUET_2_0"], ["true", "false"]
):
    spark.conf.set("spark.sql.parquet.writeLegacyFormat", legacy)
    for frame, suffix in ((df, ""), (required, "_required")):
        name = f"spark{spark.version}_legacy{legacy}_{codec}_{writer[-3:]}_dict{dictionary}{suffix}"
        staging = os.path.join(out, f"_{name}")
        (
            frame.write.mode("overwrite")
            .option("compression", codec)
            .option("parquet.writer.version", writer)
            .option("parquet.enable.dictionary", dictionary)
            .parquet(staging)
        )
        shutil.move(glob.glob(os.path.join(staging, "part-*.parquet"))[0], os.path.join(out, f"{name}.parquet"))
        shutil.rmtree(staging)
spark.stop()
