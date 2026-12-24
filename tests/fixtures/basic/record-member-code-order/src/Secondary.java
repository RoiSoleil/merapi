import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.ObjectInputStream;
import java.io.ObjectOutputStream;
import java.io.Serializable;
import java.util.function.Function;

record Secondary<E extends Exception>(String a, E e) {
    interface SerializableFunction<A, B> extends Function<A, B>, Serializable {
    }

    record Holder(String a) implements Serializable {
        SerializableFunction<String, String> f() {
            return z -> z + a;
        }
    }

    Secondary(E e) throws E {
        this("s", e);
        if (e == null) {
            throw e;
        }
    }

    String message() {
        return a + e.getMessage();
    }

    @SuppressWarnings("unchecked")
    static String roundTrip() throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        new ObjectOutputStream(bytes).writeObject(new Holder("k").f());
        ObjectInputStream in = new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray()));
        return ((Function<String, String>) in.readObject()).apply("m");
    }
}
