@SuppressWarnings("requires-automatic")
module m {
    requires autoa;
    requires transitive autob;
    requires java.sql;
    requires transitive java.logging;
    exports p;
    exports q to java.base;
}
