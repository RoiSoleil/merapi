package q;

public class Outer extends p.Base {
    long count = 33;

    static void print(String name, Object value) {
        System.out.println(name + " " + value);
    }

    class Inner {
        void run() {
            print("b <<=", Outer.super.b <<= count);
            print("b >>=", Outer.super.b >>= count);
            print("b >>>=", Outer.super.b >>>= count);
            print("s <<=", Outer.super.s <<= count);
            print("s >>=", Outer.super.s >>= count);
            print("s >>>=", Outer.super.s >>>= count);
            print("c <<=", Outer.super.c <<= count);
            print("c >>=", Outer.super.c >>= count);
            print("c >>>=", Outer.super.c >>>= count);
            print("i <<=", Outer.super.i <<= count);
            print("i >>=", Outer.super.i >>= count);
            print("i >>>=", Outer.super.i >>>= count);
            print("l <<=", Outer.super.l <<= count);
            print("l >>=", Outer.super.l >>= count);
            print("l >>>=", Outer.super.l >>>= count);
            print("boxed <<=", Outer.super.boxed <<= count);
            print("boxed >>=", Outer.super.boxed >>= count);
            print("boxed >>>=", Outer.super.boxed >>>= count);
            print("wide <<=", Outer.super.wide <<= count);
            print("wide >>=", Outer.super.wide >>= count);
            print("wide >>>=", Outer.super.wide >>>= count);
            print("shared <<=", Outer.super.shared <<= count);
            print("shared >>=", Outer.super.shared >>= count);
            print("shared >>>=", Outer.super.shared >>>= count);
            print("total <<=", Outer.super.total <<= count);
            print("total >>=", Outer.super.total >>= count);
            print("total >>>=", Outer.super.total >>>= count);
            print("literal", Outer.super.i >>= 1L);
            print("widened", Outer.super.i += 1L);
            print("narrowed", Outer.super.b *= 2.5);
            Outer.super.i <<= 2L;
            print("statement", Outer.super.i);
        }
    }

    void lambda() {
        Runnable r = () -> print("lambda", Outer.super.i >>= 1L);
        r.run();
        print("direct", super.i >>>= 1L);
    }

    public static void main(String[] args) {
        Outer outer = new Outer();
        outer.new Inner().run();
        outer.lambda();
    }
}
