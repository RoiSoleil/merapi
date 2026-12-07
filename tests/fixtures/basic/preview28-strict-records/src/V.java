import java.util.Optional;

class V {
    record R(int x, String s) {
        R {
            if (x < 0) throw new IllegalArgumentException();
        }
    }
    record S(int a) {
        S(int a) {
            this.a = a + 1;
        }
    }
    class Inner {}
    abstract static class Abs {}
    interface I {}
    void m() {
        Integer i = 1;
        Optional<String> o = Optional.empty();
        System.out.println(i + " " + o);
    }
}
