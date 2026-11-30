import java.util.Collections;
import java.util.List;
import java.util.stream.Collectors;

public class Intersection {
    public interface A {
        boolean test() throws Exception;
    }

    public interface B {
        boolean test();
    }

    static class Both implements A, B {
        @Override
        public boolean test() {
            return true;
        }
    }

    static <T extends A & B> List<T> list(T t) {
        return Collections.singletonList(t);
    }

    static <T extends A & B> boolean direct(T t) {
        return t.test();
    }

    public static void main(String[] args) {
        System.out.println(list(new Both()).stream().filter(elt -> elt.test()).collect(Collectors.toList()).size());
        System.out.println(direct(new Both()));
    }
}
