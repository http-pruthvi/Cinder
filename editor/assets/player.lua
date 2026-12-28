-- Left/right arrows move, Space jumps. Touching anything named "Coin..." collects it.
local speed = 250

function update(entity, dt, keys)
    local direction = 0
    if keys.left then direction = direction - 1 end
    if keys.right then direction = direction + 1 end

    if entity.vx then
        entity.vx = direction * speed
        if keys.space and math.abs(entity.vy) < 1 then
            entity.vy = 420
            entity.sound = "jump.wav"
        end
    else
        entity.x = entity.x + direction * speed * dt
    end

    entity.collect = "Coin"
    entity.collect_sound = "coin.wav"
end
