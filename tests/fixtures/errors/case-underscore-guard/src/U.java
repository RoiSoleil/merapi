class U {
    void b(Object o) {
        switch (o) {
            case _ when o != null -> {}
            default -> {}
        }
    }
}
