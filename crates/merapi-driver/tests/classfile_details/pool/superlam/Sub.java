package pool.superlam;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.ObjectInputStream;
import java.io.ObjectOutputStream;
import java.io.Serializable;
import java.util.function.IntSupplier;
import java.util.function.Supplier;

interface SerializableInt extends IntSupplier, Serializable {}
interface SerializableStr extends Supplier<String>, Serializable {}

public class Sub extends Base {
    class Inner {
        SerializableInt staticConst() {
            return () -> Sub.super.SK;
        }

        SerializableStr instanceConst() {
            return () -> Sub.super.fc;
        }

        SerializableInt valueConst() {
            return () -> Sub.super.fi + 1;
        }
    }

    static Object roundTrip(Object value) throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (ObjectOutputStream out = new ObjectOutputStream(bytes)) {
            out.writeObject(value);
        }
        try (ObjectInputStream in = new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray()))) {
            return in.readObject();
        }
    }

    public static void main(String[] args) throws Exception {
        Inner inner = new Sub().new Inner();
        SerializableInt sk = (SerializableInt) roundTrip(inner.staticConst());
        SerializableStr fc = (SerializableStr) roundTrip(inner.instanceConst());
        SerializableInt vc = (SerializableInt) roundTrip(inner.valueConst());
        Independent independent = new Independent();
        SerializableInt isk = (SerializableInt) roundTrip(independent.ownStatic());
        SerializableStr ifc = (SerializableStr) roundTrip(independent.ownInstance());
        System.out.println(sk.getAsInt() + " " + fc.get() + " " + vc.getAsInt() + " " + isk.getAsInt() + " " + ifc.get());
    }
}

class Independent extends Base {
    SerializableInt ownStatic() {
        return () -> Independent.super.SK;
    }

    SerializableStr ownInstance() {
        return () -> Independent.super.fc;
    }
}
