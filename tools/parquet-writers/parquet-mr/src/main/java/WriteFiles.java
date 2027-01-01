import java.io.File;
import org.apache.hadoop.conf.Configuration;
import org.apache.hadoop.fs.Path;
import org.apache.parquet.column.ParquetProperties.WriterVersion;
import org.apache.parquet.example.data.Group;
import org.apache.parquet.example.data.simple.SimpleGroupFactory;
import org.apache.parquet.hadoop.ParquetWriter;
import org.apache.parquet.hadoop.example.ExampleParquetWriter;
import org.apache.parquet.hadoop.metadata.CompressionCodecName;
import org.apache.parquet.schema.MessageType;
import org.apache.parquet.schema.MessageTypeParser;

public class WriteFiles {
    static final MessageType NESTED = MessageTypeParser.parseMessageType(
        "message m {"
            + " required int64 id;"
            + " optional binary name (UTF8);"
            + " required double score;"
            + " optional group tags (LIST) { repeated group list { optional binary element (UTF8); } }"
            + " optional group legacy_tags (LIST) { repeated binary array (UTF8); }"
            + " repeated int32 bare;"
            + " optional group attrs (MAP) { repeated group key_value { required binary key (UTF8); optional int64 value; } }"
            + " optional group inner { optional int32 a; required binary b (UTF8); }"
            + " optional group nested (LIST) { repeated group list { optional group element (LIST) { repeated group list { optional int32 element; } } } }"
            + " }");
    static final MessageType REQUIRED = MessageTypeParser.parseMessageType(
        "message m { required int64 id; required double score; required binary label (UTF8); }");

    public static void main(String[] args) throws Exception {
        File out = new File(args[0], "parquet-mr");
        out.mkdirs();
        String version = ParquetWriter.class.getPackage().getImplementationVersion();
        for (String codec : new String[] {"UNCOMPRESSED", "SNAPPY", "GZIP", "ZSTD", "LZ4_RAW"}) {
            for (WriterVersion writer : WriterVersion.values()) {
                for (boolean dictionary : new boolean[] {true, false}) {
                    String stem = String.format("parquetmr%s_%s_%s_dict%s", version, codec.toLowerCase(), writer.name().substring(8), dictionary);
                    try {
                        write(new File(out, stem + ".parquet"), NESTED, codec, writer, dictionary, false);
                        write(new File(out, stem + "_required.parquet"), REQUIRED, codec, writer, dictionary, true);
                    } catch (Exception | LinkageError e) {
                        System.err.println("skip " + stem + ": " + e);
                        new File(out, stem + ".parquet").delete();
                        new File(out, stem + "_required.parquet").delete();
                    }
                }
            }
        }
    }

    static void write(File file, MessageType schema, String codec, WriterVersion writer, boolean dictionary, boolean required) throws Exception {
        file.delete();
        SimpleGroupFactory factory = new SimpleGroupFactory(schema);
        try (ParquetWriter<Group> w = ExampleParquetWriter.builder(new Path(file.getAbsolutePath()))
                .withConf(new Configuration())
                .withType(schema)
                .withCompressionCodec(CompressionCodecName.valueOf(codec))
                .withWriterVersion(writer)
                .withDictionaryEncoding(dictionary)
                .build()) {
            for (int i = 0; i < 2000; i++) {
                Group g = factory.newGroup().append("id", (long) i).append("score", i / 3.0);
                if (required) {
                    g.append("label", "l" + (i % 13));
                } else {
                    fill(g, i);
                }
                w.write(g);
            }
        }
    }

    static void fill(Group g, int i) {
        if (i % 3 != 0) {
            g.append("name", "n" + (i % 7));
        }
        if (i % 4 != 0) {
            Group list = g.addGroup("tags");
            list.addGroup("list").append("element", "a");
            list.addGroup("list");
            list.addGroup("list").append("element", String.valueOf(i % 5));
        }
        if (i % 5 != 0) {
            Group legacy = g.addGroup("legacy_tags");
            for (int k = 0; k < i % 3; k++) {
                legacy.append("array", "t" + k);
            }
        }
        for (int k = 0; k < i % 4; k++) {
            g.append("bare", k);
        }
        if (i % 6 != 0) {
            Group map = g.addGroup("attrs");
            map.addGroup("key_value").append("key", "k").append("value", (long) i);
            map.addGroup("key_value").append("key", "j");
        }
        if (i % 7 != 0) {
            Group inner = g.addGroup("inner");
            if (i % 2 == 0) {
                inner.append("a", i);
            }
            inner.append("b", String.valueOf(i % 11));
        }
        if (i % 8 != 0) {
            Group outer = g.addGroup("nested");
            Group first = outer.addGroup("list").addGroup("element");
            first.addGroup("list").append("element", 1);
            first.addGroup("list");
            outer.addGroup("list").addGroup("element");
            outer.addGroup("list");
        }
    }
}
