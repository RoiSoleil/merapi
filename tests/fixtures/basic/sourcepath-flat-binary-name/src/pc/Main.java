package pc;

public class Main {
    public static void main(String[] args) {
        Object q = new Q$In() {
            @Override
            public String name() {
                return "anon " + super.name();
            }
        };
        System.out.println(((Q.In) q).name());
    }
}
