import java.util.function.Supplier;

public class Use {
    void run() {
        String a = p.Api.l().get(0).m();
        Supplier<String> b = p.Api.l().get(0)::m;
        String c = p.Api.l().get(0).f;
        String d = p.Api.make().S;
        Supplier<Object> e = p.Api.hiddenArray()::clone;
        String g = p.Api.make().priv();
        String h = p.Api.make().secret;
    }
}
