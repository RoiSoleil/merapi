package p;

public class E {
    interface A {
        String X = "a";
    }

    interface B {
        String X = "b";
    }

    static class Sub extends q.Base {
        String log() {
            return LOG + PKG;
        }
    }

    static class Both extends q.Base implements A, B {
        String x() {
            return X + LOG;
        }
    }

    static String viaType() {
        return Sub.LOG + new Sub().PKG;
    }
}
