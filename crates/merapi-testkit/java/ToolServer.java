import java.io.BufferedReader;
import java.io.DataOutputStream;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.spi.ToolProvider;

public class ToolServer {
    public static void main(String[] args) throws Exception {
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        DataOutputStream out = new DataOutputStream(System.out);
        String header;
        while ((header = in.readLine()) != null) {
            String[] parts = header.split(" ", 2);
            ToolProvider tool = ToolProvider.findFirst(parts[0]).orElseThrow();
            int count = Integer.parseInt(parts[1]);
            List<String> toolArgs = new ArrayList<>();
            for (int i = 0; i < count; i++) {
                toolArgs.add(in.readLine());
            }
            StringWriter stdout = new StringWriter();
            StringWriter stderr = new StringWriter();
            int code;
            try (PrintWriter o = new PrintWriter(stdout); PrintWriter e = new PrintWriter(stderr)) {
                code = tool.run(o, e, toolArgs.toArray(new String[0]));
            }
            byte[] o = stdout.toString().getBytes(StandardCharsets.UTF_8);
            byte[] e = stderr.toString().getBytes(StandardCharsets.UTF_8);
            out.writeInt(code);
            out.writeInt(o.length);
            out.write(o);
            out.writeInt(e.length);
            out.write(e);
            out.flush();
        }
    }
}
