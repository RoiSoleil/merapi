package enumabstract;

import java.util.*;
class Members {
    enum P implements java.util.function.Supplier<String> {
        A { public String get() { return "a"; } },
        B { public String get() { return "b"; } };
    }
    static class Acc {
        private static void w(Appendable a) throws java.io.IOException { a.append('c'); }
    }
    void x(Appendable a) throws java.io.IOException { Acc.w(a); }
}
