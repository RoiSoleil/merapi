import java.util.Optional;
import java.util.stream.Stream;

public class Main {
    interface Number1 {
        int number();
    }

    interface Name {
        String name();
    }

    static class A implements Number1, Name {
        public int number() {
            return 1;
        }

        public String name() {
            return "a";
        }
    }

    static class B implements Number1, Name {
        public int number() {
            return 2;
        }

        public String name() {
            return "b";
        }
    }

    public static void main(String[] args) {
        Stream.of(Optional.of(new A()), Optional.of(new B())).map(Optional::get).map(Name::name).forEach(System.out::println);
        Stream.of(Optional.of(new A()), Optional.of(new B())).map(Optional::get).map(Number1::number).forEach(System.out::println);
    }
}
