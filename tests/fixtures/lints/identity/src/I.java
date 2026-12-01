import java.util.Optional;

class I {
    void m(Integer i, Optional<String> o, Object plain) {
        synchronized (i) {
        }
        synchronized (o) {
        }
        synchronized (plain) {
        }
    }

    @SuppressWarnings("synchronization")
    void quiet(Integer i) {
        synchronized (i) {
        }
    }
}
