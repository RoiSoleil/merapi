package q;

import java.util.function.Function;
import java.util.function.Supplier;

public class Main extends p.Middle implements p.Named {
    static class Nested {
        static class Deeper {
            String run() {
                Supplier<String> lambda = () -> new Main().name("lambda");
                Function<String, String> reference = Main::name;
                return name("simple") + Main.name("type") + lambda.get() + reference.apply("reference");
            }
        }
    }

    class Inner {
        String run() {
            return Main.super.name("super") + Main.this.name("this");
        }
    }

    public static void main(String[] args) {
        System.out.println(new Nested.Deeper().run());
        System.out.println(new Main().new Inner().run());
        System.out.println(new Object() {
            String run() {
                return name("anonymous") + p.Named.name("interface");
            }
        }.run());
    }
}
