import java.util.function.Supplier;

public class D {
    int f;

    class In {
    }

    D(int k) {
        Object a = new Object() {
            Object x = D.this;
        };
        Object b = new Object() {
            int y = D.this.f;
        };
        Object c = new Object() {
            Object z = new In();
        };
        super();
    }
}
