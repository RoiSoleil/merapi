package p;

public interface Strategy {
    <T> T newInstanceOrNull(Class<T> type);
}
