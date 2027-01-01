package main

import (
	"fmt"
	"os"
	"path/filepath"

	"github.com/parquet-go/parquet-go"
	"github.com/parquet-go/parquet-go/compress"
	"github.com/parquet-go/parquet-go/compress/gzip"
	"github.com/parquet-go/parquet-go/compress/snappy"
	"github.com/parquet-go/parquet-go/compress/uncompressed"
	"github.com/parquet-go/parquet-go/compress/zstd"
)

type Row struct {
	ID    int64             `parquet:"id"`
	Name  *string           `parquet:"name,optional"`
	Score float64           `parquet:"score"`
	Tags  []string          `parquet:"tags,list"`
	Attrs map[string]string `parquet:"attrs"`
	Inner struct {
		A *int32 `parquet:"a,optional"`
		B string `parquet:"b"`
	} `parquet:"inner"`
}

func main() {
	out := os.Args[1]
	codecs := map[string]compress.Codec{"none": &uncompressed.Codec{}, "snappy": &snappy.Codec{}, "gzip": &gzip.Codec{}, "zstd": &zstd.Codec{}}
	for cn, c := range codecs {
		for _, v2 := range []bool{false, true} {
			for _, dict := range []bool{false, true} {
				name := fmt.Sprintf("go_%s_v%d_dict%v.parquet", cn, map[bool]int{false: 1, true: 2}[v2], dict)
				f, _ := os.Create(filepath.Join(out, name))
				opts := []parquet.WriterOption{parquet.Compression(c)}
				if v2 {
					opts = append(opts, parquet.DataPageVersion(2))
				}
				if !dict {
					opts = append(opts, parquet.SkipPageBounds())
				}
				w := parquet.NewGenericWriter[Row](f, opts...)
				rows := make([]Row, 500)
				for i := range rows {
					rows[i].ID = int64(i)
					if i%3 != 0 {
						s := fmt.Sprintf("n%d", i%7)
						rows[i].Name = &s
					}
					rows[i].Score = float64(i) / 3
					if i%4 != 0 {
						rows[i].Tags = []string{"a", fmt.Sprint(i % 5)}
					}
					rows[i].Attrs = map[string]string{"k": fmt.Sprint(i)}
					if i%2 == 0 {
						v := int32(i)
						rows[i].Inner.A = &v
					}
					rows[i].Inner.B = fmt.Sprint(i % 11)
				}
				if _, err := w.Write(rows); err != nil {
					panic(err)
				}
				if err := w.Close(); err != nil {
					panic(err)
				}
				f.Close()
			}
		}
	}
}
