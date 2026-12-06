package dev.smolmc;

import static dev.smolmc.MinecraftRustServer.*;

import java.nio.file.Path;
import java.util.Set;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;

/** Exercises arena-scoped registration against the encrypted Play fixture. */
public final class ArenaCommandIntegration {
  private ArenaCommandIntegration() {}

  public static void main(String[] args) throws Exception {
    try (var server = MinecraftRustServer.attach(Path.of(args[0]))) {
      var player = IntegrationTest.get(server.players().list()).stream()
          .filter(p -> p.handle().entityId() == 1).findFirst().orElseThrow();
      var events = new ArrayBlockingQueue<Event>(8);
      var subscription =
          IntegrationTest.get(server.subscribe(Set.of(EventKind.COMMAND), events::add));
      IntegrationTest.get(
          server.commands().registerInArena("arena_ready", player.world(), player.handle().uuid()));
      IntegrationTest.error(Code.PERMISSION_DENIED, server.commands().invoke("arena_ready good"));
      var event = events.poll(15, TimeUnit.SECONDS);
      IntegrationTest.check(event != null && event.text().equals("arena_ready good")
          && event.player().handle().equals(player.handle()) && event.world().equals(player.world()),
          "only the explicitly permitted player in the arena emitted a command");
      IntegrationTest.get(server.players().message(event.player().handle(), "Arena ready"));
      IntegrationTest.get(subscription.unsubscribe());
    }
    System.out.println("PASS scoped arena command over Java and encrypted Play");
  }
}
