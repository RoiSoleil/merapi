module m {
    requires java.sql;
    requires (int) java.xml;
    uses java.lang.Runnable;
    provide p.A;
    exports p;
}
