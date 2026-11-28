package app.impl;

import java.io.PrintWriter;
import java.util.spi.ToolProvider;

public class Tool implements ToolProvider {
    public String name() {
        return "single-tool";
    }

    public int run(PrintWriter out, PrintWriter err, String... args) {
        out.println("tool " + args.length);
        return 0;
    }
}
