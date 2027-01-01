S=$1
for f in $S/files/*/*.parquet; do
  n=$(basename $(dirname $f))_$(basename $f .parquet)
  for v in base main; do
    $S/tgt-$v/release/iqleb convert "$f" --to csv -o $S/out/$n.$v.csv --overwrite < /dev/null > $S/out/$n.$v.msg 2>&1; echo $? > $S/out/$n.$v.rc
  done
  if cmp -s $S/out/$n.base.csv $S/out/$n.main.csv && cmp -s $S/out/$n.base.rc $S/out/$n.main.rc && [ "$(sed 's/base/X/g;s/main/X/g' $S/out/$n.base.msg)" = "$(sed 's/base/X/g;s/main/X/g' $S/out/$n.main.msg)" ]; then echo "same rc=$(cat $S/out/$n.main.rc) $n"; else echo "DIFF base=$(cat $S/out/$n.base.rc) main=$(cat $S/out/$n.main.rc) $n"; fi
done
