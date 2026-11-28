import app.api.Greeter;

@Deprecated(since = "1.0", forRemoval = false)
module app.single {
    requires java.logging;
    requires transitive java.sql;
    requires static java.desktop;
    exports app;
    exports app.api;
    exports app.impl to java.base, java.logging;
    opens app.impl;
    opens app.api to java.logging;
    uses Greeter;
    uses java.util.spi.ToolProvider;
    provides Greeter with app.impl.Hello, app.impl.Provided;
    provides java.util.spi.ToolProvider with app.impl.Tool;
}
