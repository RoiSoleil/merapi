import java.util.ArrayList;
import java.util.List;

public class OldAttr {
    List<String> l = new ArrayList<>() {};
    List<String> m = new ArrayList<>() {};
    static int f(Object o) {
        switch (o) {
            default: return 1;
        }
    }
    static int s(String s) {
        switch (s) {
            case null: return 0;
            default: return 1;
        }
    }
    static class B { B(int x) {} }
    static class C extends B {
        C() {
            return;
            super(1);
        }
        C(int y) {
            if (y > 0) return;
            if (y < 0) return;
            super(y);
        }
    }
}
