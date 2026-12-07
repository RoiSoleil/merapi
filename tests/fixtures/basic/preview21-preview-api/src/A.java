import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;

public class A {
    public static void main(String[] args) {
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment s = arena.allocate(8);
            System.out.println(s.byteSize());
        }
    }
}
