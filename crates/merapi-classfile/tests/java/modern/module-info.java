@Deprecated
module merapi.corpus {
    requires transitive java.logging;
    requires static java.desktop;
    exports modern;
    opens modern to java.base;
    uses java.lang.Runnable;
    provides java.lang.Runnable with modern.Task;
}
