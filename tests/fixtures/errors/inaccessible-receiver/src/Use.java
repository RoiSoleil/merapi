import java.util.function.Supplier;

public class Use {
    public static void main(String[] args) {
        String direct = p.Api.make().hi();
        Supplier<String> bound = p.Api.make()::hi;
    }
}
