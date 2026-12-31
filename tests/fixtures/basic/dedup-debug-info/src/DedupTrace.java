import java.util.function.Function;

class DedupTrace {
    Function<String, Integer> first = s -> s.length();
    Function<String, Integer> second = s -> s.length();
}
