import java.lang.annotation.*;
import java.util.*;

public class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface TU {}

    record Compact(int a, @TU String s, List<@TU String> b, @TU String @TU [] c, Map<@TU String, List<@TU Integer>> m) {
        Compact {}
    }

    record Implicit(@TU String s, List<@TU String> b, @TU String @TU [] c) {}

    record Explicit(List<@TU String> b) {
        Explicit(List<@TU String> b) {
            this.b = b;
        }
    }

    record Varargs(List<@TU String> b, @TU String... c) {
        Varargs {}
    }

    public static void main(String[] args) {
        System.out.println(new Varargs(null).c().length);
    }
}
