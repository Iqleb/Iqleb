import itertools, sys, os, glob, shutil
out = sys.argv[1]
from pyspark.sql import SparkSession
from pyspark.sql.types import *
spark = (SparkSession.builder.master("local[1]").config("spark.ui.enabled", "false")
         .config("spark.sql.shuffle.partitions", "1").getOrCreate())
schema = StructType([
    StructField("id", LongType(), False),
    StructField("name", StringType(), True),
    StructField("score", DoubleType(), False),
    StructField("tags", ArrayType(StringType(), True), True),
    StructField("attrs", MapType(StringType(), LongType(), True), True),
    StructField("inner", StructType([StructField("a", IntegerType(), True), StructField("b", StringType(), False)]), True),
    StructField("nested", ArrayType(ArrayType(IntegerType(), True), True), True),
])
rows = [(i, None if i % 3 == 0 else f"n{i%7}", i / 3.0,
         None if i % 4 == 0 else ["a", None, str(i % 5)],
         None if i % 5 == 0 else {"k": i, "j": None},
         None if i % 6 == 0 else (None if i % 2 else i, str(i % 11)),
         None if i % 7 == 0 else [[1, None], [], [i]]) for i in range(2000)]
df = spark.createDataFrame(rows, schema).coalesce(1)
for legacy, codec, v in itertools.product(["true", "false"], ["none", "snappy", "gzip", "zstd"], ["PARQUET_1_0", "PARQUET_2_0"]):
    name = f"spark_legacy{legacy}_{codec}_{v[-3:]}"
    d = f"{out}/spark/_{name}"
    spark.conf.set("spark.sql.parquet.writeLegacyFormat", legacy)
    (df.write.mode("overwrite").option("compression", codec)
       .option("parquet.writer.version", v).parquet(d))
    p = glob.glob(d + "/part-*.parquet")[0]
    shutil.move(p, f"{out}/spark/{name}.parquet")
    shutil.rmtree(d)
spark.stop()

import pyarrow as pa, pyarrow.parquet as pq
t = pa.table({
    "id": pa.array(range(2000), pa.int64()),
    "name": pa.array([None if i % 3 == 0 else f"n{i%7}" for i in range(2000)]),
    "score": pa.array([i / 3 for i in range(2000)]),
    "tags": pa.array([None if i % 4 == 0 else ["a", None, str(i % 5)] for i in range(2000)], pa.list_(pa.string())),
    "inner": pa.array([None if i % 6 == 0 else {"a": None if i % 2 else i, "b": str(i % 11)} for i in range(2000)]),
    "nested": pa.array([None if i % 7 == 0 else [[1, None], [], [i]] for i in range(2000)], pa.list_(pa.list_(pa.int32()))),
})
req = pa.schema([pa.field("id", pa.int64(), nullable=False), pa.field("score", pa.float64(), nullable=False)])
treq = pa.table({"id": t["id"], "score": t["score"]}, schema=req)
for codec, ver, dp, dic in itertools.product(["none", "snappy", "gzip", "zstd", "lz4"], ["1.0", "2.4", "2.6"], ["1.0", "2.0"], [True, False]):
    n = f"arrow_{codec}_fmt{ver}_dp{dp}_dict{dic}"
    pq.write_table(t, f"{out}/arrow/{n}.parquet", compression=codec, version=ver, data_page_version=dp, use_dictionary=dic)
    pq.write_table(treq, f"{out}/arrow/{n}_required.parquet", compression=codec, version=ver, data_page_version=dp, use_dictionary=dic)
