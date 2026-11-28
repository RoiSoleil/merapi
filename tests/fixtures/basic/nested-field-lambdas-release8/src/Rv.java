import java.util.function.*;

public class Rv {
    private Long count = 0L;
    private int plain = 1;
    private String text = "t";
    private static double ratio = 1.5;

    class Inner {
        void bump() {
            count++;
            count += 2;
            ++count;
            plain *= 3;
            plain <<= 1;
            text += "!";
            ratio /= 2;
            plain++;
        }
    }

    Runnable fieldLambda(int x) {
        class Holder {
            Runnable r = () -> System.out.println("field " + x);
            Runnable s;
            {
                s = () -> System.out.println("block " + x);
            }
            public String toString() {
                r.run();
                s.run();
                return "o";
            }
        }
        Object o = new Holder();
        return () -> System.out.println(o);
    }

    Supplier<String> initLocals() {
        class Sup implements Supplier<String> {
            Supplier<String> inner = () -> {
                int y = 4;
                return new Object() { public String toString() { return "y=" + y; } }.toString();
            };
            public String get() { return inner.get(); }
        }
        return new Sup();
    }

    public static void main(String[] args) {
        Rv rv = new Rv();
        rv.new Inner().bump();
        System.out.println(rv.count + " " + rv.plain + " " + rv.text + " " + ratio);
        rv.fieldLambda(5).run();
        System.out.println(rv.initLocals().get());
    }
}
