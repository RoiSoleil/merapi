package p;

import java.util.List;
import java.util.function.Supplier;
import org.merapi.testproc.Tag;
import org.merapi.testproc.TypeTag;

public class A {
    @TypeTag String field = "f";
    List<@TypeTag String> list = List.of();
    Supplier<Object> anonymous = new Supplier<Object>() {
        @Tag
        public Object get() {
            return "anonymous";
        }
    };

    @TypeTag String name() {
        @Tag String local = "local";
        @Tag
        class Local {
        }
        return local + new Local().getClass().getSimpleName();
    }

    public static void main(String[] args) {
        System.out.println(new A().name() + " " + new A().anonymous.get());
    }
}
