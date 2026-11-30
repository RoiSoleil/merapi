import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
    static class Check<E> {
        final List<? extends E> values;

        Check(List<? extends E> values) {
            this.values = values;
        }

        @SafeVarargs
        final boolean doesNotContain(E... others) {
            return Arrays.stream(others).noneMatch(values::contains);
        }
    }

    static <E> Check<E> check(Stream<? extends E> s) {
        return new Check<>(s.collect(Collectors.toList()));
    }

    public void execute(Integer i) {}

    public void execute(Long l, String s) {}

    public static void main(String[] args) {
        System.out.println(check(Arrays.stream(Main.class.getMethods())
                .filter(m -> m.getName().equals("execute"))
                .map(Method::getParameterTypes)
                .map(types -> types[0]))
                .doesNotContain(String.class));
        List<?>[] lists = {List.of("a"), List.of(1, 2)};
        List<List<?>> firsts = Stream.of(0, 1).map(i -> lists[i]).collect(Collectors.toList());
        System.out.println(firsts);
    }
}
