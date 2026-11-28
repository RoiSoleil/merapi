import java.lang.reflect.Field;
import sun.misc.Unsafe;

class P {
    Unsafe unsafe;
    sun.misc.Signal signal;

    @SuppressWarnings("all")
    static Unsafe get() throws Exception {
        Field f = Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        return (Unsafe) f.get(null);
    }

    int size() {
        return Unsafe.ADDRESS_SIZE + sun.misc.Unsafe.ARRAY_BYTE_BASE_OFFSET;
    }
}
