import java.io.*;
import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    void test() throws IOException {
        try { throw new IOException(); } catch (@TA IOException | @TA RuntimeException e) { int y = 2; }
        try { throw new IOException(); } catch (@TA IOException e) { int y = 2; }
    }
}
