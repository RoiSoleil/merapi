import com.bogus.Missing;
import com.bogus.other.*;
import static java.lang.Math.nothing;
import java.util;
import java.util.List;
import java.awt.List;

public class Main {
    void test() {
        System.out.println("runs");
    }

    public static void main(String[] args) {
        new Main().test();
        try {
            new Hidden();
            System.out.println("no error");
        } catch (Error e) {
            System.out.println(e.getMessage());
        }
    }
}
