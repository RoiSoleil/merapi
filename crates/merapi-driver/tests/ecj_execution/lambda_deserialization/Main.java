import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.ObjectInputStream;
import java.io.ObjectOutputStream;
import java.io.Serializable;
import java.util.function.Function;

public class Main {
    static Object copy(Object o) throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        new ObjectOutputStream(bytes).writeObject(o);
        return new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray())).readObject();
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) throws Exception {
        Function<String, String> a = (Function<String, String> & Serializable) Object::toString;
        Function<Object, String> b = (Function<Object, String> & Serializable) Object::toString;
        System.out.println(((Function<String, String>) copy(a)).apply("a"));
        System.out.println(((Function<Object, String>) copy(b)).apply(12));
    }
}
