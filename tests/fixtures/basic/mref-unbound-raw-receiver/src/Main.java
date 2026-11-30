import java.util.List;
import java.util.Optional;
import java.util.stream.Stream;

public class Main {
    interface HasName<T extends HasName<T>> {
        String getName();
    }

    record Named(String name) implements HasName<Named> {
        public String getName() {
            return name;
        }
    }

    static String shortName(String s) {
        return s.substring(0, 1);
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static <T extends HasName<T>> Optional<String> render(List<Object> stack) {
        Stream<HasName> named = stack.stream().filter(HasName.class::isInstance).map(HasName.class::cast);
        return named.map(HasName<T>::getName).map(Main::shortName).findFirst();
    }

    public static void main(String[] args) {
        System.out.println(render(List.of("x", new Named("hello"))));
    }
}
