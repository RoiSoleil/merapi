module app {
    requires java.logging;
    exports app;
    uses app.Plugin;
    provides app.Plugin with app.impl.Default;
}
