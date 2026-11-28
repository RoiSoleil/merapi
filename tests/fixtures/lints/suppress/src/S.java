import java.util.ArrayList;
import java.util.List;

@SuppressWarnings("rawtypes")
class S {
    List outer;

    class Inner {
        List inner;

        void m() {
            Runnable r = new Runnable() {
                List anon;

                public void run() {
                }
            };
        }
    }

    static class Nested {
        List nested;
    }
}

class T {
    @SuppressWarnings("all")
    List all;

    @SuppressWarnings({"unchecked", "rawtypes"})
    void both(List l) {
        l.add("x");
    }

    @SuppressWarnings("unchecked")
    void onlyUnchecked(List l) {
        l.add("x");
        List<String> s = new ArrayList();
    }

    void local() {
        @SuppressWarnings("rawtypes")
        List local = new ArrayList<String>();
        List other = null;
    }

    @SuppressWarnings("deprecation")
    void deprecated() {
        new Old().old();
    }

    void notSuppressed() {
        new Old().old();
    }

    @Deprecated
    void insideDeprecated() {
        new Old().old();
    }
}

class Old {
    @Deprecated
    void old() {
    }
}

@SuppressWarnings("unknown-key")
class U {
    List raw;
}
