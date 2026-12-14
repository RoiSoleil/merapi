package misc;
abstract class BridgeBase<E extends Exception> {
    protected abstract E typed(Exception e);
}
class Bridge extends BridgeBase<RuntimeException> {
    protected RuntimeException typed(final Exception e) { return null; }
}
