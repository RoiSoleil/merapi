import java.util.List;

public class Main {
    static class B<T> {
        final String how;

        <U> B(U u) {
            how = "U " + u;
        }

        <U extends Number> B(List<U> us) {
            how = "list " + us.size();
        }
    }

    public static void main(String[] args) {
        B<String> a = new <Integer>B<String>(1) {
            @Override
            public String toString() {
                return "anon " + how;
            }
        };
        System.out.println(a);
        System.out.println(new <Integer>B<String>(List.of(1, 2)) {}.how);
        System.out.println(new <Object>B<String>(null) {}.how);
        System.out.println(new B<String>(5) {}.how);
    }
}
