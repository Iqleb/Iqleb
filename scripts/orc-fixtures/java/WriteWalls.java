import org.apache.hadoop.conf.Configuration;
import org.apache.hadoop.fs.Path;
import org.apache.orc.*;
import org.apache.orc.storage.ql.exec.vector.*;
import java.nio.file.*;

public class WriteWalls {
    public static void main(String[] args) throws Exception {
        TypeDescription schema = TypeDescription.fromString("struct<x:timestamp>");
        OrcFile.WriterOptions options = OrcFile.writerOptions(new Configuration())
            .setSchema(schema)
            .overwrite(true);
        Writer writer = OrcFile.createWriter(new Path(args[0]), options);
        VectorizedRowBatch batch = schema.createRowBatch(1000);
        TimestampColumnVector column = (TimestampColumnVector) batch.cols[0];
        for (String wall : Files.readAllLines(Paths.get(args[1]))) {
            column.set(batch.size++, java.sql.Timestamp.valueOf(wall));
        }
        writer.addRowBatch(batch);
        writer.close();
    }
}
