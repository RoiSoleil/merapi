import static java.util.concurrent.TimeUnit.*;
import java.util.concurrent.TimeUnit;
class Main {
    static final TimeUnit F = DAYS;
    int a(TimeUnit c) { switch (c) { case (DAYS): return 1; case DAYS: return 2; default: return 0; } }
    int b(TimeUnit c, TimeUnit p) { switch (c) { case p.DAYS: return 1; case DAYS: return 2; case (TimeUnit.DAYS): return 3; default: return 0; } }
    int d(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case null -> 2; case DAYS -> 3; default -> 0; }; }
    int e(TimeUnit c, TimeUnit p) { return switch (c) { case p.DAYS -> 1; case HOURS -> 3; }; }
    int f(TimeUnit c, TimeUnit p) { switch (c) { case p: return 1; case F: return 2; case (F): return 3; case 1: return 4; case "a": return 5; case Thread.State.NEW: return 6; default: return 0; } }
}
