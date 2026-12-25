module m {
    requires nope;
    requires nope;
    requires java.sql;
    requires java.sql;
    exports p to absent, absent;
    exports p to absent;
    opens p to a.b;
    opens p to a.b, a.b;
}
