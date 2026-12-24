import java.util.function.IntConsumer;
import java.util.function.IntSupplier;

public class Main {
    interface Static {
        static void accept(int i) {
            System.out.println("static " + i);
        }

        static int get() {
            return 1;
        }
    }

    interface Instance {
        void accept(int i);

        int get();
    }

    static class Impl implements Static, Instance {
        public void accept(int i) {
            System.out.println("instance " + i);
        }

        public int get() {
            return 2;
        }
    }

    static void run(IntConsumer consumer) {
        consumer.accept(4);
    }

    static <T extends Static & Instance> void test(T t) {
        IntConsumer consumer = t::accept;
        consumer.accept(3);
        IntSupplier supplier = t::get;
        System.out.println(supplier.getAsInt());
        run(t::accept);
        IntConsumer cast = ((Static & Instance) t)::accept;
        cast.accept(5);
    }

    public static void main(String[] args) {
        test(new Impl());
    }
}
