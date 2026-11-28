import java.util.List;

public class Main {
    public static void main(String[] args) {
        System.out.println(List.of("a", "b").size());
    }

    static String patched() {
        return java.util.PatchedHelper.describe(List.of("x"));
    }
}
