import java.util.function.Supplier;

public class Main {
    static class Base {
        String name() {
            return "base";
        }
    }

    interface Named {
        default String name() {
            return "named";
        }
    }

    interface Other {
        default String name() {
            return "other";
        }
    }

    static class Child extends Base implements Named, Other {
        @Override
        public String name() {
            return "child";
        }

        String all() {
            Supplier<String> self = Child.super::name;
            Supplier<String> named = Named.super::name;
            Supplier<String> other = Other.super::name;
            Supplier<String> plain = super::name;
            Runnable r = () -> System.out.println(Named.super.name());
            r.run();
            return self.get() + " " + named.get() + " " + other.get() + " " + plain.get() + " " + name() + " " + Child.super.name();
        }
    }

    public static void main(String[] args) {
        System.out.println(new Child().all());
    }
}
