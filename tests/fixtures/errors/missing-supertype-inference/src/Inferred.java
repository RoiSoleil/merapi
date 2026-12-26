import java.util.*;
import java.util.function.*;
import l.*;

class Inferred {
    static <T> T id(T t) {
        return t;
    }

    static <T> T sup(Supplier<T> s) {
        return s.get();
    }

    Object allowed(YA y) {
        List<YA> l = List.of(y);
        Object o = id(y);
        return "" + y + l + o;
    }

    void lub(YA y) {
        List.of(y, "a");
    }

    void target(YB y) {
        YB z = id(y);
    }

    void supplied(YC y) {
        YC z = sup(() -> y);
    }

    void arrays(YD y) {
        Arrays.asList(new YD[0], new String[0]);
    }

    void switched(YF y) {
        switch (y) {
            default -> {
            }
        }
    }
}
