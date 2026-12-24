import java.util.function.LongSupplier;
import java.util.function.Supplier;

public class Main {
    static <T> T id(T t) {
        return t;
    }

    static <T> String record(Supplier<T> supplier) {
        return "reference " + supplier.get();
    }

    static String record(LongSupplier supplier) {
        return "primitive " + supplier.getAsLong();
    }

    public static void main(String[] args) {
        boolean flag = args.length == 0;
        System.out.println(record(() -> flag ? id(4L) : 4L));
        System.out.println(record(() -> flag ? 5L : 6L));
        System.out.println(record(() -> switch (args.length) {
            case 0 -> id(7L);
            default -> id(8L);
        }));
    }
}
