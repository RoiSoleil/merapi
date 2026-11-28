module app {
    requires java.logging;
    exports app;
    exports nothing.here;
    uses java.util.spi.ToolProvider;
    uses app.Missing;
    uses java.util.Nope;
    provides java.util.spi.ToolProvider with app.Tool, app.Abstract;
}
