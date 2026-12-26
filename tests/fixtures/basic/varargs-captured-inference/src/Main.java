import java.util.*;
import java.util.stream.*;

public class Main {
    static <T> T head(List<? extends T> l) {
        return l.get(0);
    }

    static <T> List<T> copy(Collection<? extends T> c) {
        return new ArrayList<>(c);
    }

    public static void main(String[] args) {
        List<String> a = Arrays.asList(head(new ArrayList<>(Stream.of("a", "b").collect(Collectors.toCollection(ArrayList::new)))));
        List<String> b = Arrays.asList(head(copy(Stream.of("c").collect(Collectors.toCollection(ArrayList::new)))));
        System.out.println(a + " " + b);
    }
}
