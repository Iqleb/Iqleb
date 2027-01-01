import org.apache.hadoop.conf.Configuration;
import org.apache.hadoop.fs.Path;
import org.apache.orc.*;
import org.apache.orc.storage.ql.exec.vector.*;

public class WriteLongs {
    public static void main(String[] args) throws Exception {
        TypeDescription schema = TypeDescription.fromString("struct<x:bigint>");
        OrcFile.Version version = args[1].equals("0.11") ? OrcFile.Version.V_0_11 : OrcFile.Version.V_0_12;
        OrcFile.WriterOptions options = OrcFile.writerOptions(new Configuration())
            .setSchema(schema)
            .overwrite(true)
            .version(version);
        Writer writer = OrcFile.createWriter(new Path(args[0]), options);
        VectorizedRowBatch batch = schema.createRowBatch(10);
        LongColumnVector column = (LongColumnVector) batch.cols[0];
        long[] values = {Long.MIN_VALUE, Long.MAX_VALUE, Long.MAX_VALUE - 1};
        for (long value : values) {
            column.vector[batch.size++] = value;
        }
        writer.addRowBatch(batch);
        writer.close();
    }
}
