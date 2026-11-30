import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.ObjectInputStream;
import java.io.ObjectOutputStream;
import java.io.Serializable;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

public class Dup {
    interface S extends Supplier<String>, Serializable {
    }

    interface F extends Function<String, String>, Serializable {
    }

    static String id(String s) {
        return "id " + s;
    }

    static List<Object> all() {
        List<Object> all = new ArrayList<>();
        all.add((S) () -> "a");
        all.add((S) () -> "b");
        all.add((S) () -> "c");
        all.add((S) () -> "d");
        all.add((S) () -> "e");
        all.add((S) () -> "f");
        all.add((S) () -> "g");
        all.add((S) () -> "h");
        all.add((S) () -> "i");
        all.add((S) () -> "j");
        all.add((S) () -> "k");
        all.add((S) () -> "l");
        all.add((F) Dup::id);
        return all;
    }

    static F again() {
        return Dup::id;
    }

    static void run() throws Exception {
        List<Object> all = all();
        all.add(again());
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (ObjectOutputStream out = new ObjectOutputStream(bytes)) {
            out.writeObject(all);
        }
        try (ObjectInputStream in = new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray()))) {
            for (Object o : (List<?>) in.readObject()) {
                if (o instanceof S s) {
                    System.out.println(s.get());
                } else {
                    System.out.println(((F) o).apply("x"));
                }
            }
        }
    }
}
