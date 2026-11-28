package app;

import java.sql.Connection;
import jdk.internal.misc.Unsafe;
import java.util.logging.Logger;

public class Tool implements java.util.spi.ToolProvider {
    java.sql.Driver driver;
    java.awt.Point point;
    Logger logger;
    sun.nio.ch.Net net;

    public String name() {
        return "tool";
    }

    public int run(java.io.PrintWriter out, java.io.PrintWriter err, String... args) {
        return 0;
    }
}
